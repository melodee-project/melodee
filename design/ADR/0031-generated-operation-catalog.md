---
id: ADR-0031
title: "Generated operation catalog for the pinned surface"
status: Accepted
record_kind: decision
scope: component
components:
  - cli
categories:
  - cli
  - contracts
  - code-generation
  - administration
summary: "C6 generates a deterministic operation catalog from the pinned OpenAPI artifact while reviewed Rust owns command policy, safeguards and output."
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
  - ADR-0029
related_adrs:
  - ADR-0016
  - ADR-0029
legacy_ids:
  - cli/0008
  - design/adr/cli/0008-generated-operation-catalog.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0031. Historical status is preserved."
---

# ADR 0031 — Generated operation catalog for the pinned surface

## 1. Context and problem statement

The `1.0.1` contract publishes 183 operations, 76 of them administrative, across
catalog, reporting, jobs, storage, auth, artwork, providers and legacy surfaces.
A fully handwritten route table would drift silently. A full generated SDK would
introduce generated command and CLI policy that reviewers cannot inspect, and it
would need a generator dependency far larger than this repository's needs.

The record therefore separates generated metadata from reviewed policy: a
deterministic operation catalog is generated from the pinned OpenAPI artifact,
while command hierarchy, confirmations, output policy, typed request construction
and destructive safeguards remain in reviewed Rust. The catalog is a pinned
record of the surface, not a generated command implementation.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The `1.0.1` contract publishes 183 operations (76 administrative) across catalog, reporting, jobs, storage, auth, artwork, providers and legacy surfaces. | Legacy CLI record 0008 (`cli/0008`) | Defines the size and heterogeneity of the surface |
| A fully handwritten route table would drift silently. | Legacy CLI record 0008 (`cli/0008`) | Requires generated metadata |
| A full generated SDK would introduce generated command/CLI policy reviewers cannot inspect. | Legacy CLI record 0008 (`cli/0008`) | Rejects full generation |
| A full generated SDK would need a generator dependency far larger than this repository's needs. | Legacy CLI record 0008 (`cli/0008`) | Rejects full generation on dependency grounds |
| Generate a deterministic operation catalog from the pinned artifact at `src/generated/operations.rs`. | Legacy CLI record 0008 (`cli/0008`) | Fixes the generated artifact and location |
| The catalog records operation id, method, path, tag, required granular scope, path/query parameters, request/response media and schema names. | Legacy CLI record 0008 (`cli/0008`) | Defines the catalog fields |
| Do not hand-edit the generated file. | Legacy CLI record 0008 (`cli/0008`) | Generated content must stay reproducible |
| Keep command hierarchy, confirmations, output policy and typed request construction in reviewed Rust (`src/admin.rs`). | Legacy CLI record 0008 (`cli/0008`) | Policy is reviewable, not generated |
| Keep destructive safeguards, profile/token handling and JSON/CSV/SSE behavior in reviewed Rust. | Legacy CLI record 0008 (`cli/0008`) | Safety behavior is not generated |
| Generate route scopes from the same route classes enforced by the API. | Legacy CLI record 0008 (`cli/0008`) | Scope metadata follows server authority |
| Test that every administrative operation has a named CLI command and scope. | Legacy CLI record 0008 (`cli/0008`) | Machine-checked C6 coverage |
| Provide `admin api OPERATION_ID` as a low-level escape hatch driven by the generated metadata. | Legacy CLI record 0008 (`cli/0008`) | Covers operations without a named command without inventing routes |
| Gate `scripts/generate-openapi-client.py --check`. | Legacy CLI record 0008 (`cli/0008`) | Prevents stale or unreviewed regeneration |
| A contract refresh must regenerate and review the diff. | Legacy CLI record 0008 (`cli/0008`) | Keeps the catalog aligned to the pinned artifact |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Generated operation catalog plus reviewed Rust command policy | Deterministic coverage of 183 operations, reviewable safety policy, no large generator dependency (recorded) | The catalog exposes schema names and media types without generated DTO coverage for every heterogeneous admin response | Selected by the legacy record |
| Fully handwritten route table | Not recorded as an advantage in the legacy record | Would drift silently as the contract changes | Rejected |
| Full generated SDK | Not recorded as an advantage in the legacy record | Introduces generated command/CLI policy reviewers cannot inspect and a generator dependency far larger than this repository's needs | Rejected |
| `admin api OPERATION_ID` escape hatch instead of inventing named commands for every operation | Low-level escape hatch driven by generated metadata (recorded) | Must not bypass `--yes` for non-GET and must not invent routes | Selected as the low-level escape hatch |

## 4. Decision

A deterministic operation catalog is generated from the pinned OpenAPI artifact
at `src/generated/operations.rs`, recording operation id, method, path, tag,
required granular scope, path/query parameters, request/response media and schema
names. The file is not hand-edited.

Command hierarchy, confirmations, output policy and typed request construction
remain in reviewed Rust (`src/admin.rs`). That is where destructive safeguards,
profile/token handling and JSON/CSV/SSE behavior belong. Route scopes are
generated from the same route classes enforced by the API, and a test asserts
that every administrative operation has a named CLI command and scope.

`admin api OPERATION_ID` is a low-level escape hatch driven by the generated
metadata; it does not invent routes and does not bypass `--yes` for non-GET.
`scripts/generate-openapi-client.py --check` gates the repository, and a contract
refresh must regenerate and review the diff.

The catalog exposes schema names and media types without claiming generated DTO
coverage for every heterogeneous admin response. Common report, job and storage
request bodies are constructed explicitly and tested; complex rare bodies are sent
as documented JSON where the contract is generic. C6 coverage is machine checked,
not asserted only in prose. A future full SDK generator can replace the catalog
without changing the CLI hierarchy.

## 5. Rationale

Recorded rationale: a fully handwritten route table would drift silently as the
183-operation contract changes; a full generated SDK would introduce generated
command and CLI policy that reviewers cannot inspect and would need a generator
dependency far larger than this repository's needs. The chosen split keeps the
surface deterministic and machine-checked while leaving destructive safeguards
and output policy in reviewed Rust.

Inferred from the recorded decision text: separating generated metadata from
reviewed policy lets the repository prove coverage mechanically without allowing
generated code to own confirmations or `--yes` behavior, which is exactly where
an opaque generator would be least reviewable. This inference is not attributed
to the record's author or approver.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0031-C01 | A deterministic operation catalog MUST be generated from the pinned OpenAPI artifact at `src/generated/operations.rs`. | V01 |
| ADR-0031-C02 | The catalog MUST record operation id, method, path, tag, required granular scope, path/query parameters, request/response media and schema names. | V02 |
| ADR-0031-C03 | The generated file MUST NOT be hand-edited. | V03 |
| ADR-0031-C04 | Command hierarchy, confirmations, output policy and typed request construction MUST remain in reviewed Rust (`src/admin.rs`). | V04 |
| ADR-0031-C05 | Destructive safeguards, profile/token handling and JSON/CSV/SSE behavior MUST remain in reviewed Rust. | V05 |
| ADR-0031-C06 | Route scopes MUST be generated from the same route classes enforced by the API, and a test MUST assert that every administrative operation has a named CLI command and scope. | V06 |
| ADR-0031-C07 | `admin api OPERATION_ID` MUST be driven by generated metadata, MUST NOT invent routes and MUST NOT bypass `--yes` for non-GET. | V07 |
| ADR-0031-C08 | `scripts/generate-openapi-client.py --check` MUST gate the repository, and a contract refresh MUST regenerate and review the diff. | V08 |
| ADR-0031-C09 | Common report, job and storage request bodies MUST be constructed explicitly and tested; complex rare bodies MAY be sent as documented JSON only where the contract is generic. | V09 |
| ADR-0031-C10 | The catalog MUST NOT claim generated DTO coverage for every heterogeneous admin response. | V10 |

## 7. Consequences and trade-offs

### Positive consequences

- The 183-operation surface is represented deterministically and gated.
- Administrative coverage is machine checked rather than asserted in prose.
- Destructive safeguards, confirmations and output policy stay reviewable in
  Rust.
- A future full SDK generator can replace the catalog without changing the CLI
  hierarchy.

### Negative consequences and risks

- The catalog exposes schema names and media types but does not generate DTOs for
  every heterogeneous admin response.
- Complex rare request bodies must be sent as documented JSON where the contract
  is generic, which is less typed than explicit construction.
- The `admin api` escape hatch is powerful and must not become a route-invention
  or confirmation-bypass path.
- Regeneration requires review of the diff on every contract refresh.

### Compatibility and product behavior

C6 coverage is derived from the pinned contract, so contract changes surface as
catalog changes and require regeneration and review. The CLI command hierarchy and
user-visible safeguards remain reviewed Rust and are not generated. This record
does not change the API contract or the CLI's published behavior beyond the C6
administrative surface.

## 8. Security, privacy and data integrity

Destructive safeguards, profile/token handling and JSON/CSV/SSE behavior remain in
reviewed Rust rather than generated code, which keeps sensitive behavior
inspectable. The `admin api` escape hatch must not bypass `--yes` for non-GET,
limiting accidental destructive calls. Scopes are generated from the same route
classes enforced by the API, so the CLI's declared authority follows server
policy. The catalog records schema names and media types without exposing
credentials or personal data, and no new trust boundary is introduced.

## 9. Performance, memory and operational implications

No performance or memory measurement is recorded. The catalog is generated build
metadata over a pinned contract, and regeneration is a reviewable step on contract
refresh. The `admin api` path is a low-level escape hatch rather than a
performance optimization. No latency, throughput or resource target is stated,
and none is asserted here.

## 10. Implementation, migration and recovery

Implemented as a generated `src/generated/operations.rs` catalog derived from the
pinned artifact, with reviewed Rust in `src/admin.rs` owning command hierarchy,
confirmations, output policy, typed request construction, destructive safeguards,
profile/token handling and JSON/CSV/SSE behavior. Route scopes come from the same
route classes enforced by the API; a test asserts every administrative operation
has a named CLI command and scope. `admin api OPERATION_ID` is driven by the
generated metadata. `scripts/generate-openapi-client.py --check` gates the
repository, and a contract refresh regenerates and reviews the diff. The record
migrated from `design/adr/cli/0008-generated-operation-catalog.md` to the
canonical flat directory on 2026-12-05; pre-migration recovery is a Git operation
on the migration change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0031-C01 | Run the generator and compare the output with the committed catalog | Catalog is deterministically generated from the pinned artifact | Planned — no execution evidence recorded in the legacy record |
| V02 | ADR-0031-C02 | Review generated entries for the recorded fields | Every required field is present for each operation | Planned — no execution evidence recorded |
| V03 | ADR-0031-C03 | Check that regeneration reproduces the file and review bypass conventions | Generated file is not hand-edited | Planned — no execution evidence recorded |
| V04 | ADR-0031-C04 | Review of `src/admin.rs` for command hierarchy, confirmations, output policy and typed request construction | Policy remains in reviewed Rust | Planned — no execution evidence recorded |
| V05 | ADR-0031-C05 | Review of destructive safeguards, profile/token handling and JSON/CSV/SSE behavior | Safety behavior remains in reviewed Rust | Planned — no execution evidence recorded |
| V06 | ADR-0031-C06 | Machine-check test that every administrative operation has a named CLI command and scope | Coverage check passes for all 76 administrative operations | Recorded — the legacy record states C6 coverage is machine checked; no output cited |
| V07 | ADR-0031-C07 | Negative tests for invented routes and non-GET calls without `--yes` | No route invention and no confirmation bypass | Planned — no execution evidence recorded |
| V08 | ADR-0031-C08 | Gate run of `scripts/generate-openapi-client.py --check` and diff review on refresh | Stale catalog fails the gate; refresh diff is reviewed | Planned — no execution evidence recorded |
| V09 | ADR-0031-C09 | Tests for common report/job/storage bodies and documented generic JSON handling | Explicit bodies are tested; generic JSON is used only where the contract is generic | Recorded — the legacy record states common bodies are constructed explicitly and tested; no output cited |
| V10 | ADR-0031-C10 | Review of catalog claims and generated coverage statements | No claim of generated DTO coverage for every admin response | Planned — no execution evidence recorded |

The legacy record contains no test output or gate log, so "Recorded" entries
reflect statements in the legacy text and no check is claimed as Passed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0029](0029-openapi-client.md) | Extends the pinned-artifact client approach to the administrative operation surface |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Ecosystem versioning governs the contract version the catalog is generated from |
| Related | [ADR-0029](0029-openapi-client.md) | The handwritten typed C3 client that the generated catalog complements |
| Reference | [ADR-0025](0025-contract-first.md) | The contract authority that requires the pinned artifact and drift checks |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Records the old path, legacy identifiers and preserved metadata for this migration |

The generated catalog path (`src/generated/operations.rs`) and the gate script
(`scripts/generate-openapi-client.py --check`) are stated in the legacy record as
CLI-repository-relative paths.

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Recorded and migrated | Migration under the project-owner instruction of 2026-12-05 | `date_recorded` is the date the record was committed to this repository; see [OWNER-DECISION.md](../evidence/adr-migration/OWNER-DECISION.md) |
| Not recorded | Recorded legacy status: accepted for C6 | Not recorded | The original creation date, approval date, authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0031 |
| Not recorded | Accepted (historical status preserved) | Not recorded | Historical status is preserved and is not reapproved or automatically demoted by the migration |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It normalizes a recorded legacy decision;
the generated-catalog boundary and the reviewed-Rust policy split are preserved as
recorded.

Outstanding items:

- The original approval authority, reference and dates were not preserved
  (exception LEGACY-APPROVAL-0031). Resolving that gap requires a separate owner
  confirmation or durable approval artifact.
- The catalog does not generate DTOs for every heterogeneous admin response;
  complex rare bodies use documented generic JSON where the contract is generic.
- A future full SDK generator remains a future decision; it can replace the
  catalog without changing the CLI hierarchy.
- No test output or gate log is cited; verification is Planned or Recorded, never
  Passed.
